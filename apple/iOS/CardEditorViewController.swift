// Editing a card, in a sheet. Return in the title saves and closes; the
// description takes multiple lines. Existing cards get Done, Tomorrow and
// Delete buttons.

import UIKit

final class CardEditorViewController: UIViewController, UITextFieldDelegate {
    private enum Mode {
        case new(day: String?, column: String)
        case edit(CardInfo)
    }

    private let model = AppModel.shared
    private let mode: Mode
    private let titleField = UITextField()
    private let descriptionView = UITextView()
    private let placeholder = UILabel()

    static func new(day: String?, column: String) -> UIViewController {
        wrap(CardEditorViewController(mode: .new(day: day, column: column)))
    }

    static func edit(_ card: CardInfo) -> UIViewController {
        wrap(CardEditorViewController(mode: .edit(card)))
    }

    private static func wrap(_ editor: CardEditorViewController) -> UIViewController {
        let nav = UINavigationController(rootViewController: editor)
        // A solid sheet: the board showing through makes the text muddy.
        nav.view.backgroundColor = .systemBackground
        if let sheet = nav.sheetPresentationController {
            // Full height: iOS draws shorter sheets as see-through glass.
            sheet.detents = [.large()]
            sheet.prefersGrabberVisible = false
        }
        return nav
    }

    private init(mode: Mode) {
        self.mode = mode
        super.init(nibName: nil, bundle: nil)
    }

    required init?(coder: NSCoder) { fatalError() }

    private var existing: CardInfo? {
        if case .edit(let card) = mode { return card }
        return nil
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .systemBackground
        navigationItem.title = existing == nil ? "New Card" : DayFormat.columnTitle(existing!.column)
        navigationItem.leftBarButtonItem = UIBarButtonItem(
            systemItem: .cancel, primaryAction: UIAction { [weak self] _ in self?.dismiss(animated: true) })
        let save = UIBarButtonItem(
            systemItem: .done, primaryAction: UIAction { [weak self] _ in self?.save() })
        save.style = .done
        navigationItem.rightBarButtonItem = save

        titleField.font = UIFontMetrics(forTextStyle: .title2).scaledFont(for: .systemFont(ofSize: 22, weight: .semibold))
        titleField.adjustsFontForContentSizeCategory = true
        titleField.placeholder = "Title"
        titleField.returnKeyType = .done
        titleField.enablesReturnKeyAutomatically = false
        titleField.clearButtonMode = .whileEditing
        titleField.delegate = self
        titleField.text = existing?.title

        descriptionView.font = UIFontMetrics(forTextStyle: .body).scaledFont(for: .systemFont(ofSize: 16))
        descriptionView.adjustsFontForContentSizeCategory = true
        descriptionView.textColor = .label
        descriptionView.text = existing?.description
        descriptionView.backgroundColor = .clear
        descriptionView.textContainerInset = .zero
        descriptionView.textContainer.lineFragmentPadding = 0
        placeholder.text = "Description"
        placeholder.font = descriptionView.font
        placeholder.textColor = .placeholderText
        placeholder.isHidden = !(existing?.description.isEmpty ?? true)
        NotificationCenter.default.addObserver(
            forName: UITextView.textDidChangeNotification, object: descriptionView, queue: .main
        ) { [weak self] _ in self?.placeholder.isHidden = !(self?.descriptionView.text.isEmpty ?? true) }

        let stack = UIStackView(arrangedSubviews: [titleField, divider(), descriptionView])
        stack.axis = .vertical
        stack.spacing = Space.s
        stack.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(stack)
        placeholder.translatesAutoresizingMaskIntoConstraints = false
        descriptionView.addSubview(placeholder)
        NSLayoutConstraint.activate([
            stack.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor, constant: Space.m),
            stack.leadingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.leadingAnchor, constant: Space.l),
            stack.trailingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.trailingAnchor, constant: -Space.l),
            stack.bottomAnchor.constraint(equalTo: view.keyboardLayoutGuide.topAnchor, constant: -Space.m),
            placeholder.topAnchor.constraint(equalTo: descriptionView.topAnchor),
            placeholder.leadingAnchor.constraint(equalTo: descriptionView.leadingAnchor),
        ])

        if let card = existing { setUpActions(for: card) }
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        // A new card starts typing right away.
        if existing == nil { titleField.becomeFirstResponder() }
    }

    private func divider() -> UIView {
        let line = UIView()
        line.backgroundColor = .separator
        line.heightAnchor.constraint(equalToConstant: 1 / UIScreen.main.scale).isActive = true
        return line
    }

    /// Done, Tomorrow, Long-running and Delete in the bottom toolbar.
    private func setUpActions(for card: CardInfo) {
        let onBoard = card.column != "sidebar"
        let isDone = card.column == "done"
        var items: [UIBarButtonItem] = []
        if onBoard {
            items.append(UIBarButtonItem(
                primaryAction: UIAction(title: isDone ? "Not Done" : "Mark Done") { [weak self] _ in
                    self?.saveText()
                    self?.model.toggleDone(card)
                    self?.dismiss(animated: true)
                }))
            items.append(.flexibleSpace())
            items.append(UIBarButtonItem(
                primaryAction: UIAction(title: "Tomorrow") { [weak self] _ in
                    self?.saveText()
                    self?.model.sendToTomorrow(card)
                    self?.dismiss(animated: true)
                }))
        } else {
            items.append(UIBarButtonItem(
                primaryAction: UIAction(title: "Move to Today") { [weak self] _ in
                    self?.saveText()
                    self?.model.moveToDay(card)
                    self?.dismiss(animated: true)
                }))
        }
        items.append(.flexibleSpace())
        let delete = UIBarButtonItem(
            systemItem: .trash, primaryAction: UIAction { [weak self] _ in
                self?.model.delete(card)
                self?.dismiss(animated: true)
            })
        delete.tintColor = .systemRed
        items.append(delete)
        toolbarItems = items
        navigationController?.isToolbarHidden = false
    }

    func textFieldShouldReturn(_ textField: UITextField) -> Bool {
        save()
        return false
    }

    private func save() {
        saveText()
        dismiss(animated: true)
    }

    /// Writes the fields; an empty new card is discarded.
    private func saveText() {
        let title = (titleField.text ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        let description = descriptionView.text ?? ""
        switch mode {
        case .new(let day, let column):
            guard !title.isEmpty || !description.isEmpty else { return }
            _ = try? model.planner.create(title: title, description: description, day: day, column: column)
        case .edit(let card):
            guard title != card.title || description != card.description else { return }
            model.planner.updateText(id: card.id, title: title, description: description)
        }
        model.changed()
    }
}
