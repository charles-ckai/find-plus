using find_plus.ViewModels.Navigate;
using find_plus.Views.NavigateViews;
using ReactiveUI;
using System;

namespace find_plus
{
	public class AppViewLocator : IViewLocator
	{
		public IViewFor? ResolveView<T>(T? viewModel, string? contract = null)
		{
			return viewModel switch
			{
				DirectoryViewModel context => new DirectoryView { DataContext = context },
				SearchViewModel context => new SearchView { DataContext = context },
				OpenFolderViewModel context => new OpenFolderView { DataContext = context },
				FileTreeViewModel context => new FileTreeView { DataContext = context },

				_ => throw new ArgumentOutOfRangeException(nameof(viewModel))
			};
		}
	}
}
