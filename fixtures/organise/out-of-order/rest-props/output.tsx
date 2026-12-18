export const ContainerBlock = ({ block, ...switchProps }: ContainerBlockProps) => {
  const { theme } = switchProps;

  const parentWidth = useContext(LayoutWidthContext);

  const [width, setWidth] = useState<number | undefined>(undefined);

  return <Block block={block} theme={theme} width={width ?? parentWidth} onLayout={(e) => setWidth(e.nativeEvent.layout.width)} />;
};
