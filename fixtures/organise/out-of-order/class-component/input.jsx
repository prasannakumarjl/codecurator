import React, { Component } from 'react';
import { Text, View } from 'react-native';

export default class OrderList extends Component {
  render() {
    return <View>{this.state.orders.map(this.renderOrder)}</View>;
  }

  renderOrder = (order) => <Text key={order.id}>{order.name}</Text>;

  componentWillUnmount() {
    clearInterval(this.timer);
  }

  // Refresh every 30 seconds.
  componentDidMount() {
    this.timer = setInterval(this.handleRefresh, 30000);
  }

  handleRefresh = () => {
    this.props.onRefresh();
  };

  state = { orders: this.props.initialOrders };

  static defaultProps = { initialOrders: [] };

  timer = null;

  constructor(props) {
    super(props);
    this.started = Date.now();
  }
}
