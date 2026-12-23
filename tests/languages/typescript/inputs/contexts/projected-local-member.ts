import type { Host } from "./external";
declare const context: { host: Host & { getRoot(): string } };
const { host } = context;
host.getRoot;
