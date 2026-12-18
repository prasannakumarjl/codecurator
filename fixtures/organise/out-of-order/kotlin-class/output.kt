package com.example.orders

class OrderViewModel(private val repository: OrderRepository) : ViewModel() {
    private val _orders = MutableStateFlow(emptyList<Order>())

    init {
        refresh()
    }

    val orders: StateFlow<List<Order>> = _orders

    constructor() : this(OrderRepository())

    fun refresh() {
        viewModelScope.launch { _orders.value = repository.load(PAGE_SIZE) }
    }

    companion object {
        const val PAGE_SIZE = 20
    }

    data class Filter(val query: String)
}
