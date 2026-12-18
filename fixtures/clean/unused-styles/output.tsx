import { StyleSheet, Text } from 'react-native';

export function Title() {
  return <Text style={styles.title}>Hi</Text>;
}

const styles = StyleSheet.create({
  title: { fontSize: 20 },
});

const dynamicStyles = StyleSheet.create({
  a: { flex: 1 },
  b: { flex: 2 },
});

export function Pick({ k }: { k: 'a' | 'b' }) {
  return <Text style={dynamicStyles[k]}>x</Text>;
}
