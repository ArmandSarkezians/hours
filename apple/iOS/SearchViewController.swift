// Search results, under the board's search bar: every card on every day,
// done or not, and long-running tasks.

import UIKit

final class SearchViewController: UITableViewController, UISearchResultsUpdating {
    private let model = AppModel.shared
    private var results: [CardInfo] = []
    private var query = ""

    override func viewDidLoad() {
        super.viewDidLoad()
        tableView.register(UITableViewCell.self, forCellReuseIdentifier: "result")
        tableView.keyboardDismissMode = .onDrag
    }

    func updateSearchResults(for controller: UISearchController) {
        query = controller.searchBar.text ?? ""
        results = query.trimmingCharacters(in: .whitespaces).isEmpty ? [] : model.planner.search(query: query)
        tableView.reloadData()
    }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int { results.count }

    override func tableView(_ tableView: UITableView, cellForRowAt path: IndexPath) -> UITableViewCell {
        let cell = tableView.dequeueReusableCell(withIdentifier: "result", for: path)
        let card = results[path.row]
        var content = UIListContentConfiguration.subtitleCell()
        content.text = card.title.isEmpty ? "Untitled" : card.title
        var place = DayFormat.columnTitle(card.column)
        if let day = card.day { place += " · " + DayFormat.short(day) }
        content.secondaryText = place
        content.secondaryTextProperties.color = .secondaryLabel
        if card.column == "done" {
            content.image = UIImage(systemName: "checkmark.circle.fill")
            content.imageProperties.tintColor = Palette.tint("green").accent
        } else {
            content.image = UIImage(systemName: "circle")
            content.imageProperties.tintColor = .tertiaryLabel
        }
        cell.contentConfiguration = content
        return cell
    }

    override func tableView(_ tableView: UITableView, didSelectRowAt path: IndexPath) {
        let card = results[path.row]
        tableView.deselectRow(at: path, animated: true)
        if let day = card.day { model.go(to: day) }
        // Present from the board once the search UI is out of the way.
        let presenter = presentingViewController
        presenter?.navigationItem.searchController?.isActive = false
        DispatchQueue.main.async {
            let top = presenter?.navigationController?.topViewController ?? presenter
            top?.present(CardEditorViewController.edit(card), animated: true)
        }
    }
}
