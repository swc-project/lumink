const { spawn } = require('node:child_process');
const { EventEmitter } = require('node:events');

// A fragmented body is allocated once and copied once. Keep exact wire bytes
// separately from decoded messages so protocol evidence is never reconstructed.
class Frames {
  constructor(consume) {
    this.consume = consume;
    this.header = [];
    this.delimiter = 0;
    this.body = null;
    this.offset = 0;
  }

  push(chunk) {
    let start = 0;
    while (start < chunk.length) {
      if (this.body === null) {
        const byte = chunk[start++];
        this.header.push(byte);
        const delimiter = [13, 10, 13, 10];
        this.delimiter = byte === delimiter[this.delimiter] ? this.delimiter + 1 : byte === 13 ? 1 : 0;
        if (this.delimiter !== 4) continue;
        const headers = Buffer.from(this.header).toString('ascii').slice(0, -4).split('\r\n');
        const lengths = headers.filter(line => /^content-length:/iu.test(line)).map(line => line.slice(line.indexOf(':') + 1).trim());
        if (lengths.length !== 1 || !/^\d+$/u.test(lengths[0])) throw new Error('expected one Content-Length header');
        const length = Number(lengths[0]);
        if (!Number.isSafeInteger(length) || length <= 0) throw new Error('invalid Content-Length');
        this.body = Buffer.alloc(length);
        this.header = [];
        this.delimiter = 0;
        this.offset = 0;
      }
      const count = Math.min(this.body.length - this.offset, chunk.length - start);
      chunk.copy(this.body, this.offset, start, start + count);
      this.offset += count;
      start += count;
      if (this.offset === this.body.length) {
        const body = this.body;
        this.body = null;
        this.consume({ message: JSON.parse(body.toString('utf8')), body });
      }
    }
  }

  finish() {
    if (this.body !== null || this.header.length) throw new Error('truncated LSP frame');
  }
}

const acknowledgements = new Set([
  'window/workDoneProgress/create', 'client/registerCapability', 'client/unregisterCapability',
  'workspace/semanticTokens/refresh', 'workspace/diagnostic/refresh',
  'workspace/inlayHint/refresh', 'workspace/codeLens/refresh',
]);

class Client extends EventEmitter {
  constructor(command, { cwd, env = process.env, onRequest, timeout = 60000 } = {}) {
    super();
    this.timeout = timeout;
    this.onRequest = onRequest;
    this.sequence = 0;
    this.pending = new Map();
    this.messages = [];
    this.incoming = [];
    this.sent = [];
    this.received = [];
    this.stderr = [];
    this.failure = null;
    this.process = spawn(command[0], command.slice(1), { cwd, env, stdio: ['pipe', 'pipe', 'pipe'] });
    this.frames = new Frames(frame => this.receive(frame));
    this.process.stdout.on('data', chunk => {
      this.received.push(chunk);
      try { this.frames.push(chunk); } catch (error) { this.fail(error); }
    });
    this.process.stderr.on('data', chunk => this.stderr.push(chunk));
    this.process.stdin.on('error', error => this.fail(error));
    this.process.on('error', error => this.fail(error));
    this.closed = new Promise(resolve => this.process.once('close', (code, signal) => {
      this.exit = { code, signal };
      try { this.frames.finish(); } catch (error) { this.fail(error); }
      this.fail(new Error(`server closed (${code ?? signal})`));
      resolve(this.exit);
    }));
  }

  fail(error) {
    this.failure ??= error;
    for (const { reject } of this.pending.values()) reject(error);
    this.pending.clear();
    this.emit('failure', error);
  }

  send(message) {
    if (this.failure) throw this.failure;
    const body = Buffer.from(JSON.stringify(message));
    const wire = Buffer.concat([Buffer.from(`Content-Length: ${body.length}\r\n\r\n`), body]);
    this.sent.push(wire);
    this.messages.push({ direction: 'client', message });
    this.process.stdin.write(wire);
    return message;
  }

  notify(method, params) { return this.send({ jsonrpc: '2.0', method, ...(params === undefined ? {} : { params }) }); }

  receive(frame) {
    const { message } = frame;
    this.messages.push({ direction: 'server', message });
    if (message.method) {
      this.incoming.push(message);
      if (Object.hasOwn(message, 'id')) {
        try {
          let result;
          if (this.onRequest) result = this.onRequest(message);
          if (result === undefined && !acknowledgements.has(message.method)) throw new Error(`unhandled server request: ${message.method}`);
          this.send({ jsonrpc: '2.0', id: message.id, result: result ?? null });
        } catch (error) {
          this.send({ jsonrpc: '2.0', id: message.id, error: { code: -32601, message: error.message } });
          this.fail(error);
        }
      }
      this.emit('message', message);
    } else {
      const pending = this.pending.get(message.id);
      if (!pending) return this.fail(new Error(`unexpected response id: ${message.id}`));
      this.pending.delete(message.id);
      if (message.error) pending.reject(new Error(`${pending.method}: ${JSON.stringify(message.error)}`));
      else pending.resolve({ ...frame, request: pending.request });
    }
  }

  async requestFrame(method, params, id = this.sequence + 1) {
    this.sequence = Math.max(this.sequence, id);
    const request = { jsonrpc: '2.0', id, method, ...(params === undefined ? {} : { params }) };
    let timer;
    try {
      return await new Promise((resolve, reject) => {
        timer = setTimeout(() => { this.pending.delete(id); reject(new Error(`timeout: ${method}`)); }, this.timeout);
        this.pending.set(id, { method, request, resolve, reject });
        try { this.send(request); } catch (error) { this.pending.delete(id); reject(error); }
      });
    } finally { clearTimeout(timer); }
  }

  async request(method, params, id) { return (await this.requestFrame(method, params, id)).message; }

  async waitFor(predicate) {
    const seen = this.incoming.find(predicate);
    if (seen) return seen;
    if (this.failure) throw this.failure;
    let listener, failure, timer;
    try {
      return await new Promise((resolve, reject) => {
        listener = message => { if (predicate(message)) resolve(message); };
        failure = reject;
        this.on('message', listener);
        this.on('failure', failure);
        timer = setTimeout(() => reject(new Error('timeout waiting for server notification')), this.timeout);
      });
    } finally {
      clearTimeout(timer);
      this.off('message', listener);
      this.off('failure', failure);
    }
  }

  async stop({ allowedExitCodes = [0] } = {}) {
    let shutdownError;
    if (!this.exit) {
      if (this.failure) this.process.kill('SIGKILL');
      else {
        try {
          await this.request('shutdown');
          this.notify('exit');
        } catch (error) {
          shutdownError = error;
          this.process.kill('SIGKILL');
        }
      }
    }
    const timer = setTimeout(() => this.process.kill('SIGKILL'), 10000);
    try {
      const exit = await this.closed;
      if (shutdownError) throw shutdownError;
      if (!allowedExitCodes.includes(exit.code)) throw new Error(`server exited with ${exit.code ?? exit.signal}`);
      return exit;
    } finally {
      clearTimeout(timer);
      if (!this.exit) this.process.kill('SIGKILL');
    }
  }
}

module.exports = { Client, Frames };
