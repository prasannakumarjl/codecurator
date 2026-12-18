// @flow
import React, { useState } from 'react';
import { Text } from 'react-native';

type Props = {| title: string |};

export function Title({ title }: Props) {
  const onPress = () => {};
  const [open, setOpen] = useState(false);
  return <Text onPress={onPress}>{title}</Text>;
}
