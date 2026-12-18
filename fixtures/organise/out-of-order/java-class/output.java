package com.example.orders;

import java.util.List;

public class OrderService {
    private static final Logger LOG = Logger.getLogger("orders");

    static {
        LOG.info("loaded");
    }

    private final OrderRepository repository;
    private int calls = 0;

    /** Creates the service. */
    public OrderService(OrderRepository repository) {
        this.repository = repository;
    }

    public List<Order> list() {
        return repository.findAll();
    }

    @Override
    public String toString() {
        return "OrderService";
    }

    static class Cache {}
}
