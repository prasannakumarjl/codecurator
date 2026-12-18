export function Avatar(props: AvatarProps) {
  const [failed, setFailed] = useState(false);
  const { uri, size = DEFAULT_SIZE } = props;
  const style = { width: size, height: size };

  return failed ? <Initials /> : <Image source={{ uri }} style={style} onError={() => setFailed(true)} />;
}
