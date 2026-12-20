import 'package:flutter_test/flutter_test.dart';
import 'package:shop/cart.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() {
    Database.open();
  });

  tearDownAll(() {
    Database.close();
  });

  group('Cart', () {
    late Cart cart;

    setUp(() {
      cart = Cart();
    });

    tearDown(() {
      cart.clear();
    });

    test('adds an item', () {
      cart.add('tea');
      expect(cart.items, hasLength(1));
    });

    test('starts empty', () {
      expect(cart.items, isEmpty);
    });
  });

  testWidgets('shows the total', (tester) async {
    await tester.pumpWidget(const CartTotal());
    expect(find.text('£0.00'), findsOneWidget);
  });
}
