import 'package:flutter/material.dart';

class OrderCard extends StatefulWidget {
  final String orderId;

  @override
  State<OrderCard> createState() => _OrderCardState();

  const OrderCard({super.key, required this.orderId});
}

class _OrderCardState extends State<OrderCard> {
  @override
  Widget build(BuildContext context) {
    return Column(children: [_buildHeader(), Text('$_count')]);
  }

  /// Header with the order id.
  Widget _buildHeader() => Text(widget.orderId);

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  void _increment() => setState(() => _count++);

  @override
  void initState() {
    super.initState();
    _controller.addListener(_increment);
  }

  int _count = 0;
  final _controller = ScrollController();
  static const _step = 1;

  bool get isEmpty => _count == 0; // shown in the header
}
