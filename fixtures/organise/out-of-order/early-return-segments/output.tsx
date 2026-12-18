export function Profile({ user }: { user?: User }) {
  const [menuOpen, setMenuOpen] = useState(false);

  const onLogout = () => logout();

  if (!user) {
    return null;
  }

  const fullName = `${user.first} ${user.last}`;

  const onEdit = () => navigate('EditProfile');

  return <Card title={fullName} onEdit={onEdit} onLogout={onLogout} open={menuOpen} onToggle={() => setMenuOpen(!menuOpen)} />;
}
