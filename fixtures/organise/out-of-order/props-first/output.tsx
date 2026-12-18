export function Avatar(props: AvatarProps) {
  const { uri, size = DEFAULT_SIZE } = props;

  const [failed, setFailed] = useState(false);

  const style = { width: size, height: size };

  return failed ? <Initials /> : <Image source={{ uri }} style={style} onError={() => setFailed(true)} />;
}
