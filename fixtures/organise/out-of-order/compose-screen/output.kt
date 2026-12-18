package com.example.orders

import androidx.compose.runtime.Composable
import androidx.compose.ui.tooling.preview.Preview

private val PADDING = 16.dp
private val sample = OrdersState(emptyList())

data class OrdersState(val orders: List<Order>)

@Composable
fun OrdersScreen(state: OrdersState, modifier: Modifier = Modifier) {
    LazyColumn(modifier.padding(PADDING)) {
        items(state.orders) { OrderRow(it) }
    }
}

/** One row. */
@Composable
private fun OrderRow(order: Order) {
    Text(order.title)
}

private fun Order.label(): String = "#$id"

@Preview(name = "Empty (light)", showBackground = true)
@Composable
private fun OrdersScreenPreview() {
    OrdersScreen(state = OrdersState(emptyList()))
}
