import 'package:flutter/material.dart';

class OrderCard extends StatefulWidget {
  const OrderCard({super.key, required this.orderId});

  final String orderId;

  @override
  State<OrderCard> createState() => _OrderCardState();
}

class _OrderCardState extends State<OrderCard> {
  static const _step = 1;

  int _count = 0;
  final _controller = ScrollController();

  bool get isEmpty => _count == 0; // shown in the header

  @override
  void initState() {
    super.initState();
    _controller.addListener(_increment);
  }

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  void _increment() => setState(() => _count++);

  /// Header with the order id.
  Widget _buildHeader() => Text(widget.orderId);

  @override
  Widget build(BuildContext context) {
    return Column(children: [_buildHeader(), Text('$_count')]);
  }
}
