export function Checkout() {
  const basket = useBasket();
  const theme = useTheme();

  const [step, setStep] = useState(0);

  return <Steps color={theme.primary} count={basket.count} step={step} onNext={() => setStep(step + 1)} />;
}
