import { Link, type ErrorBoundaryProps } from 'expo-router';
import { Stack } from 'expo-router';
import { Text } from 'react-native';

export function ErrorBoundary({ error }: ErrorBoundaryProps) {
  const message = error.message;
  return (
    <Link href="/">
      <Text>{message}</Text>
    </Link>
  );
}

export default function Layout() {
  return (
    <Stack>
      <Stack.Screen name="index" />
    </Stack>
  );
}
