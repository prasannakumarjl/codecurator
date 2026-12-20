package store

import (
	"testing"

	"github.com/stretchr/testify/suite"
)

type StoreSuite struct {
	suite.Suite
	db *DB
}

func (s *StoreSuite) SetupSuite() {
	s.db = Open()
}

func (s *StoreSuite) SetupTest() {
	s.db.Begin()
}

func (s *StoreSuite) TearDownTest() {
	s.db.Reset()
}

func (s *StoreSuite) TestSave() {
	s.Require().NoError(s.db.Save(s.item()))
}

func (s *StoreSuite) TestLoad() {
	s.Require().NotNil(s.db)
}

func (s *StoreSuite) item() Item {
	return Item{ID: 1}
}

func TestStore(t *testing.T) {
	suite.Run(t, new(StoreSuite))
}
