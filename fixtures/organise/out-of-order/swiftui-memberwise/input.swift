import SwiftUI

// No init: the memberwise initialiser takes stored properties in order, so they stay as written.
struct Badge: View {
    var body: some View {
        Text(label).foregroundColor(color)
    }

    @State private var pressed = false
    let label: String
    var color: Color = .blue

    @ViewBuilder
    private func icon() -> some View {
        Image(systemName: "star")
    }

    private var isEmpty: Bool { label.isEmpty }
}
