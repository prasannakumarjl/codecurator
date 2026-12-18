export const ContainerBlock = ({ block, ...switchProps }: ContainerBlockProps) => {
  const [width, setWidth] = useState<number | undefined>(undefined);
  const { theme } = switchProps;
  const parentWidth = useContext(LayoutWidthContext);

  return <Block block={block} theme={theme} width={width ?? parentWidth} onLayout={(e) => setWidth(e.nativeEvent.layout.width)} />;
};
