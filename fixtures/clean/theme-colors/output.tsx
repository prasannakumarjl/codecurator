import React from 'react';
import {StyleSheet, Text, View} from 'react-native';
import {colors} from './theme/colors';

export function Badge({label}: {label: string}) {
  return (
    <View style={[styles.badge, {borderColor: colors.primary}]}>
      <Text style={styles.text} selectionColor={colors.white}>
        {label}
      </Text>
      <Icon name="star" color={colors.gray[500]} />
      <Icon name="warn" color="#ff7043" />
      {/* curator-ignore */}
      <Icon name="keep" color="#000000" />
    </View>
  );
}

const styles = StyleSheet.create({
  badge: {
    backgroundColor: colors.gray[100],
    shadowColor: colors.black,
    padding: 4,
  },
  text: {
    color: colors.overlay,
    fontFamily: '#hash-not-a-colour',
  },
});

function Icon(_: {name: string; color: string}) {
  return null;
}
