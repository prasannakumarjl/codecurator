package orders

import (
	"errors"
	"sync"
)

const pageSize = 20

var ErrNotFound = errors.New("not found")

var registry []string

func init() {
	registry = append(registry, "orders")
}

// Store keeps orders in memory.
type Store struct {
	mu     sync.Mutex
	orders []Order
}

func NewStore() *Store {
	return &Store{}
}

// Load reads the orders.
func (s *Store) Load() ([]Order, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.orders, nil
}

type Order struct {
	ID string
}

func (o Order) Valid() bool { return o.ID != "" }

func helper() {}
