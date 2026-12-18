import React, { forwardRef, memo, useImperativeHandle, useRef, useState } from 'react';
import { Pressable, Text, TextInput } from 'react-native';

export const Badge = memo(function Badge({ count }: { count: number }) {
  const [seen, setSeen] = useState(false);

  const label = count > 99 ? '99+' : String(count);

  const onPress = () => setSeen(true);

  return (
    <Pressable onPress={onPress}>
      <Text>{seen ? '' : label}</Text>
    </Pressable>
  );
});

export const SearchInput = memo(
  forwardRef<{ focus: () => void }, { placeholder: string }>(({ placeholder }, ref) => {
    const inputRef = useRef<TextInput>(null);

    useImperativeHandle(ref, () => ({ focus: () => inputRef.current?.focus() }));

    return <TextInput ref={inputRef} placeholder={placeholder} />;
  }),
);

export default function Screen() {
  const [query, setQuery] = useState('');

  const onChange = (text: string) => setQuery(text);

  return <SearchInput placeholder={query} onChangeText={onChange} />;
}
