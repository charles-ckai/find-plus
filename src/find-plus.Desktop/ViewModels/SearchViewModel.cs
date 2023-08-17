using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using find_plus.Common.Search;
using find_plus.Desktop.Models;
using find_plus.Search;
using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Desktop.ViewModels
{
	public partial class SearchViewModel : ObservableObject
	{
		private SearchManager searchManager;

		private MainViewModel mainViewModel;

		private object locker = new object();
		public SearchViewModel(SearchManager searchManager, MainViewModel mainViewModel)
		{
			this.searchManager = searchManager;
			this.mainViewModel = mainViewModel;

			Task.Run(() =>
			{
				while (true)
				{
					Task.Delay(300);
					try
					{
						if (searchManager.SearchResultQueues.TryDequeue(out var queue))
						{
							SearchManager_NewSearchResultEvent(queue);
						}
					}
					catch (Exception e)
					{


					}


				}
			});
		}

		private void SearchManager_NewSearchResultEvent(SearchResultItem searchResultItem)
		{

			if (searchResultItem == null)
				return;
			var searchItem = SearchResults.FirstOrDefault(x => x.FullPath == searchResultItem.FullPath);

			App.Current.Dispatcher.Invoke(() =>
			{

				if (searchItem == null)
					SearchResults.Add(new SearchResult()
					{
						FullPath = searchResultItem.FullPath,
						FileName = searchResultItem.FileName,
						Matchs = new ObservableCollection<SearchMatch>() { searchResultItem.Match }
					});
				else
					searchItem.Matchs.Add(searchResultItem.Match);
			});





		}

		[ObservableProperty]
		private SearchInfoModel searchInfo = new SearchInfoModel();

		[ObservableProperty]
		private ObservableCollection<SearchResult> searchResults = new ObservableCollection<SearchResult>();

		[RelayCommand]
		private async Task Search()
		{
			_ = Task.Run(() =>
			{
				SearchResults.Clear();
				searchManager.Start(new SearchParameter
				{
					SearchDirectoryPath = mainViewModel.CurrentDirPath,
					Keywords = searchInfo.Keywords,
					MatchCase = searchInfo.MatchCase,
					MatchWholeWord = searchInfo!.MatchWholeWord,

				});
			});
		}
		[RelayCommand]
		private async Task CancelSearch()
		{
			searchManager.CancelSearch();
		}

		[RelayCommand]
		private async Task ClearResult()
		{
			
			App.Current.Dispatcher.Invoke(() =>
			{
				SearchResults.Clear();
			});
			searchManager.SearchResultQueues.Clear();

		}
		[RelayCommand]
		private async Task RefreshSearch()
		{
			await ClearResult();
			await Search();
		}
	}
}
