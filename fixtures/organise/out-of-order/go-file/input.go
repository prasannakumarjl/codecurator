package orders

import (
	"errors"
	"sync"
)

// Load reads the orders.
func (s *Store) Load() ([]Order, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.orders, nil
}

func helper() {}

// Store keeps orders in memory.
type Store struct {
	mu     sync.Mutex
	orders []Order
}

var ErrNotFound = errors.New("not found")

func NewStore() *Store {
	return &Store{}
}

const pageSize = 20

type Order struct {
	ID string
}

func (o Order) Valid() bool { return o.ID != "" }

func init() {
	registry = append(registry, "orders")
}

var registry []string
