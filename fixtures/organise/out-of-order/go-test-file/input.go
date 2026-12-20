package cart

import (
	"os"
	"testing"
)

func newCart(t *testing.T) *Cart {
	t.Helper()
	return &Cart{}
}

func TestAdd(t *testing.T) {
	c := newCart(t)
	c.Add("tea")
	if len(c.Items) != 1 {
		t.Fatal("want one item")
	}
}

func BenchmarkAdd(b *testing.B) {
	for i := 0; i < b.N; i++ {
		(&Cart{}).Add("tea")
	}
}

var fixtureDir = "testdata"

func TestMain(m *testing.M) {
	os.Exit(m.Run())
}

func ExampleCart_Add() {
	c := &Cart{}
	c.Add("tea")
	// Output:
}

func TestRemove(t *testing.T) {
	c := newCart(t)
	c.Remove("tea")
}
