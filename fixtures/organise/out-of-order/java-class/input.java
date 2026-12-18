package com.example.orders;

import java.util.List;

public class OrderService {
    public List<Order> list() {
        return repository.findAll();
    }

    /** Creates the service. */
    public OrderService(OrderRepository repository) {
        this.repository = repository;
    }

    private static final Logger LOG = Logger.getLogger("orders");

    private final OrderRepository repository;
    private int calls = 0;

    static {
        LOG.info("loaded");
    }

    @Override
    public String toString() {
        return "OrderService";
    }

    static class Cache {}
}
