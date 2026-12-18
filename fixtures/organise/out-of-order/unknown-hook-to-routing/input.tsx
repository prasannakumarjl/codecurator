export function Checkout() {
  const [step, setStep] = useState(0);
  const basket = useBasket();
  const theme = useTheme();

  return <Steps color={theme.primary} count={basket.count} step={step} onNext={() => setStep(step + 1)} />;
}
