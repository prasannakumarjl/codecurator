import React from 'react';

class Counter extends React.Component<{ start: number }> {
  handleTick = () => this.setState({ count: this.state.count + this.step });

  step = 2;

  state = { count: this.props.start * this.step };

  render() {
    return null;
  }

  static [Symbol.iterator] = null;
}

export class Clock extends React.PureComponent {
  ticks = 0;

  label = `ticks: ${this.ticks}`;

  componentDidMount() {}

  render() {
    return null;
  }
}
