export function Menu({ categories }: Props) {
  const { t } = useTranslation();

  const title = t('menu.title');

  const renderHeader = () => <Text>{title}</Text>;
  const renderCategory = ({ item }: { item: Category }) => <Text>{item.name}</Text>;

  return <FlatList data={categories} ListHeaderComponent={renderHeader} renderItem={renderCategory} />;
}
