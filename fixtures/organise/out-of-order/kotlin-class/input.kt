package com.example.orders

class OrderViewModel(private val repository: OrderRepository) : ViewModel() {
    companion object {
        const val PAGE_SIZE = 20
    }

    fun refresh() {
        viewModelScope.launch { _orders.value = repository.load(PAGE_SIZE) }
    }

    private val _orders = MutableStateFlow(emptyList<Order>())

    init {
        refresh()
    }

    val orders: StateFlow<List<Order>> = _orders

    data class Filter(val query: String)

    constructor() : this(OrderRepository())
}
