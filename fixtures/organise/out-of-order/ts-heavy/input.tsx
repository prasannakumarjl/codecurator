type Row<T> = { id: string; value: T };

export function DataTable<T extends object>({ rows, columns }: { rows: Row<T>[]; columns: (keyof T)[] }) {
  const onSort = (key: keyof T) => setSortKey(key);
  const visible = useMemo(() => rows.slice(0, PAGE) satisfies Row<T>[], [rows]);
  const [sortKey, setSortKey] = useState<keyof T | null>(null);
  const sizes = { small: 8, large: 16 } as const;
  const { data } = useQuery({ queryKey: ['table', sortKey] as const, queryFn: () => fetchRows<T>(sortKey!) });

  return <Table rows={data ?? visible} columns={columns} sizes={sizes} onSort={onSort} />;
}
