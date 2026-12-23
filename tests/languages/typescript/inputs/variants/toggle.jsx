import { Component } from "react";

export class Toggle extends Component {
  #open = false;

  render() {
    return <button onClick={() => { this.#open = !this.#open; }}>
      {this.#open ? "Close" : "Open"}
    </button>;
  }
}
