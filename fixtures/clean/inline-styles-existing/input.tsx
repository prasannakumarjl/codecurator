import React from 'react';
import {FlatList, StyleSheet, Text, View} from 'react-native';

const header = <View style={{height: 1}} />;

export function Card({title, wide, items}: {title: string; wide: boolean; items: string[]}) {
  return (
    <View style={[styles.card, {marginTop: 8, padding: -4}]}>
      <Text style={{fontWeight: '600', fontSize: 16}}>{title}</Text>
      <Text style={{ fontWeight: '600',  fontSize: 16 }}>{title}</Text>
      <View style={{width: wide ? 200 : 100}} />
      <View style={{...base, flex: 1}} />
      <div style={{padding: 2}} />
      {/* dynamic stays */}
      <FlatList
        data={items}
        contentContainerStyle={{paddingBottom: 24}}
        renderItem={({item}) => <Text style={{color: 'gray', transform: [{rotate: '45deg'}]}}>{item}</Text>}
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
  text: {
    color: 'red',
  },
});
