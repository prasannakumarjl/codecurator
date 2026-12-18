import React from 'react';
import {StyleSheet, View} from 'react-native';

function useStyles() {
  return StyleSheet.create({box: {flex: 1}});
}

export function Box() {
  const styles = useStyles();
  return <View style={[styles.box, {margin: 4}]} />;
}
