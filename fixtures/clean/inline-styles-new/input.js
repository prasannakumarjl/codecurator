import React from 'react'
import {Text, View} from 'react-native'

export default function Empty() {
  return (
    <View style={{flex: 1, alignItems: 'center'}}>
      <Text style={{opacity: 0.5}}>Nothing here</Text>
    </View>
  )
}
