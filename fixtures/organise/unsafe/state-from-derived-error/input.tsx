import React, { useState } from 'react';
import { Text } from 'react-native';

export function Greeting({ firstName, lastName }: { firstName: string; lastName: string }) {
  const fullName = `${firstName} ${lastName}`;
  const [name, setName] = useState(fullName);

  return <Text onPress={() => setName('')}>{name}</Text>;
}
