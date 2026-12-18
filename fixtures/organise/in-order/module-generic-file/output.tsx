import { StyleSheet, Text } from 'react-native';

const GREETING = 'Hello';

function greet(name: string) {
  return `${GREETING}, ${name}`;
}

type Props = { name: string };

export function Hello({ name }: Props) {
  return <Text style={styles.text}>{greet(name)}</Text>;
}

Hello.displayName = 'Hello';

const styles = StyleSheet.create({ text: { fontSize: 16 } });
