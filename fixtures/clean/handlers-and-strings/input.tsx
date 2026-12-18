import React, {useCallback} from 'react';
import {Button, Text, TextInput, View} from 'react-native';

export function Checkout({total}: {total: number}) {
  const onCancel = () => {};
  const handleHelp = useCallback(() => {}, []);
  const onDone = () => {
    // Intentionally empty: the parent closes the sheet.
  };
  return (
    <View>
      <Text>Order total</Text>
      <Text>{total}</Text>
      <Text>&middot;</Text>
      <Trans>Thanks for your order</Trans>
      <TextInput placeholder="Promo code" />
      <Button title="Pay now" onPress={() => {}} />
      <Button title={'Cancel'} onPress={onCancel} onLongPress={handleHelp} />
      <Button title="?" onPress={onDone} />
    </View>
  );
}
