import React, { memo } from 'react';
import { StyleSheet, Text, View } from 'react-native';

const MAX = 40;

// Shortens long titles.
function format(s: string) {
  return s.slice(0, MAX);
}

type BadgeProps = { label: string };

function Badge({ label }: BadgeProps) {
  return <Text>{label}</Text>;
}

type Props = { title: string };

function Card({ title }: Props) {
  return (
    <View style={styles.box}>
      <Badge label={format(title)} />
    </View>
  );
}

Card.displayName = 'Card';

const styles = StyleSheet.create({ box: { padding: 8 } });

export default memo(Card);
