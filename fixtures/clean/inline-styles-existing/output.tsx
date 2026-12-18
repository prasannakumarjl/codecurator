import React from 'react';
import {FlatList, StyleSheet, Text, View} from 'react-native';

const header = <View style={{height: 1}} />;

export function Card({title, wide, items}: {title: string; wide: boolean; items: string[]}) {
  return (
    <View style={[styles.card, styles.view]}>
      <Text style={styles.text}>{title}</Text>
      <Text style={styles.text}>{title}</Text>
      <View style={{width: wide ? 200 : 100}} />
      <View style={{...base, flex: 1}} />
      <div style={{padding: 2}} />
      {/* dynamic stays */}
      <FlatList
        data={items}
        contentContainerStyle={styles.flatListContentContainer}
        renderItem={({item}) => <Text style={styles.text2}>{item}</Text>}
      />
      <View
        // curator-ignore
        style={{flex: 2}}
      />
    </View>
  );
}

const base = {flex: 1};

const styles = StyleSheet.create({
  card: {
    borderRadius: 8,
  },
  view: {
    marginTop: 8,
    padding: -4,
  },
  text: {
    fontWeight: '600',
    fontSize: 16,
  },
  flatListContentContainer: {
    paddingBottom: 24,
  },
  text2: {
    color: 'gray',
    transform: [{rotate: '45deg'}],
  },
});
