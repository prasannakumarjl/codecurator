import SwiftUI

struct OrderRow: View {
    var body: some View {
        HStack {
            header
            Text("\(count)")
        }
    }

    // Tapping bumps the counter.
    func increment() {
        count += 1
    }

    @State private var count = 0
    let title: String
    @Binding var isSelected: Bool
    @Environment(\.dismiss) private var dismiss

    private var header: some View {
        Text(title)
    }

    init(title: String, isSelected: Binding<Bool>) {
        self.title = title
        self._isSelected = isSelected
    }

    enum Style { case plain, bold }
}
