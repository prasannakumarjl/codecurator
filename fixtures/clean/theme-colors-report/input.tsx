import React from 'react';
import {StyleSheet, Text, View} from 'react-native';

export function Badge({label}: {label: string}) {
  return (
    <View style={[styles.badge, {borderColor: '#1e88e5'}]}>
      <Text style={styles.text} selectionColor="#fff">
        {label}
      </Text>
      <Icon name="star" color={'#9e9e9e'} />
      <Icon name="warn" color="#ff7043" />
      {/* curator-ignore */}
      <Icon name="keep" color="#000000" />
    </View>
  );
}

const styles = StyleSheet.create({
  badge: {
    backgroundColor: '#F5F5F5',
    shadowColor: 'black',
    padding: 4,
  },
  text: {
    color: 'rgba(0,0,0,0.5)',
    fontFamily: '#hash-not-a-colour',
  },
});

function Icon(_: {name: string; color: string}) {
  return null;
}
