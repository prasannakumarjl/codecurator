import React, { useEffect, useState } from 'react';
import { Text } from 'react-native';

export function Counter() {
  const [count, setCount] = useState(0);

  useEffect(() => {
    console.log('mounted');
  }, []);

  return <Text onPress={() => setCount(count + 1)}>{count}</Text>;
}
