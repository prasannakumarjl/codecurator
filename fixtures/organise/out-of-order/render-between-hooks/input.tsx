export function Menu({ categories }: Props) {
  const renderHeader = () => <Text>{title}</Text>;
  const { t } = useTranslation();
  const renderCategory = ({ item }: { item: Category }) => <Text>{item.name}</Text>;
  const title = t('menu.title');

  return <FlatList data={categories} ListHeaderComponent={renderHeader} renderItem={renderCategory} />;
}
