import 'package:flutter_test/flutter_test.dart';
import 'package:shop/cart.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  group('Cart', () {
    test('adds an item', () {
      cart.add('tea');
      expect(cart.items, hasLength(1));
    });

    tearDown(() {
      cart.clear();
    });

    late Cart cart;

    setUp(() {
      cart = Cart();
    });

    test('starts empty', () {
      expect(cart.items, isEmpty);
    });
  });

  tearDownAll(() {
    Database.close();
  });

  testWidgets('shows the total', (tester) async {
    await tester.pumpWidget(const CartTotal());
    expect(find.text('£0.00'), findsOneWidget);
  });

  setUpAll(() {
    Database.open();
  });
}
