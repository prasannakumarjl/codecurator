export function Profile({ user }: { user?: User }) {
  const onLogout = () => logout();
  const [menuOpen, setMenuOpen] = useState(false);

  if (!user) {
    return null;
  }

  const onEdit = () => navigate('EditProfile');
  const fullName = `${user.first} ${user.last}`;

  return <Card title={fullName} onEdit={onEdit} onLogout={onLogout} open={menuOpen} onToggle={() => setMenuOpen(!menuOpen)} />;
}
