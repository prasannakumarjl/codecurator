import React, { useEffect, useState } from 'react';
import { Text } from 'react-native';

export function Counter() {
  useEffect(() => {
    console.log('mounted');
  }, []);

  const [count, setCount] = useState(0);

  return <Text onPress={() => setCount(count + 1)}>{count}</Text>;
}
