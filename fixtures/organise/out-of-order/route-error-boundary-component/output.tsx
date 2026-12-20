import { Text } from 'react-native';

import { Link, type ErrorBoundaryProps, Stack } from 'expo-router';

export default function Layout() {
  return (
    <Stack>
      <Stack.Screen name="index" />
    </Stack>
  );
}

export function ErrorBoundary({ error }: ErrorBoundaryProps) {
  const message = error.message;
  return (
    <Link href="/">
      <Text>{message}</Text>
    </Link>
  );
}
