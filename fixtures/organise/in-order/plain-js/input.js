import React, { useCallback, useState } from 'react';
import { FlatList, Text } from 'react-native';

import { useDispatch } from 'react-redux';

const ProductList = ({ products }) => {
  const dispatch = useDispatch();

  const [selected, setSelected] = useState(null);

  const onSelect = useCallback(
    (id) => {
      setSelected(id);
      dispatch({ type: 'product/selected', id });
    },
    [dispatch],
  );

  const renderItem = ({ item }) => (
    <Text onPress={() => onSelect(item.id)}>{item.id === selected ? `> ${item.name}` : item.name}</Text>
  );

  return <FlatList data={products} renderItem={renderItem} />;
};

export default ProductList;
