import React, { memo } from 'react';
import { StyleSheet, Text, View } from 'react-native';

const styles = StyleSheet.create({ box: { padding: 8 } });

function Badge({ label }: BadgeProps) {
  return <Text>{label}</Text>;
}

type BadgeProps = { label: string };

function Card({ title }: Props) {
  return (
    <View style={styles.box}>
      <Badge label={format(title)} />
    </View>
  );
}

const MAX = 40;

// Shortens long titles.
function format(s: string) {
  return s.slice(0, MAX);
}

type Props = { title: string };

Card.displayName = 'Card';

export default memo(Card);
