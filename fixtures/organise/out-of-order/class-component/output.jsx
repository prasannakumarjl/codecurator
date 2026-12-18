import React, { Component } from 'react';
import { Text, View } from 'react-native';

export default class OrderList extends Component {
  static defaultProps = { initialOrders: [] };

  state = { orders: this.props.initialOrders };

  timer = null;

  constructor(props) {
    super(props);
    this.started = Date.now();
  }

  // Refresh every 30 seconds.
  componentDidMount() {
    this.timer = setInterval(this.handleRefresh, 30000);
  }

  componentWillUnmount() {
    clearInterval(this.timer);
  }

  handleRefresh = () => {
    this.props.onRefresh();
  };

  renderOrder = (order) => <Text key={order.id}>{order.name}</Text>;

  render() {
    return <View>{this.state.orders.map(this.renderOrder)}</View>;
  }
}
