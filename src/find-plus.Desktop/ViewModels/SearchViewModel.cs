using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using find_plus.Common.Search;
using find_plus.Desktop.Models;
using find_plus.Search;
using find_plus.Search.ImageOcr;
using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Linq;
using System.Text;
using System.Threading.Tasks;
using System.Windows;

namespace find_plus.Desktop.ViewModels
{
	public partial class SearchViewModel : ObservableObject
	{
		private SearchManager searchManager;

		private MainViewModel mainViewModel;


		private DateTime time = DateTime.Now;
		private object locker = new object();
		public SearchViewModel(SearchManager searchManager, MainViewModel mainViewModel)
		{
			this.searchManager = searchManager;
			this.mainViewModel = mainViewModel;
			searchManager.SearchResultStartEvent += SearchManager_SearchResultStartEvent;
			searchManager.SearchResultFinishEvent += SearchManager_SearchResultFinishEvent;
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

		private void SearchManager_SearchResultFinishEvent(SearchResultItem searchResultItem)
		{
			IsSearching = false;
		}

		private void SearchManager_SearchResultStartEvent(SearchResultItem searchResultItem)
		{
			IsSearching = true;
		}

		private void SearchManager_NewSearchResultEvent(SearchResultItem searchResultItem)
		{

			if (searchResultItem == null)
				return;
			var searchItem = SearchResults.FirstOrDefault(x => x.FullPath == searchResultItem.FullPath);






			if (searchItem == null)
			{
				var res = new SearchResult()
				{
					FullPath = searchResultItem.FullPath,
					FileName = searchResultItem.FileName,
					Matchs = new ObservableCollection<SearchMatchBase>() { searchResultItem.Match }
				};

				App.Current.Dispatcher.Invoke(() =>
				{
					SearchResults.Add(res);
				});


			}

			else
			{
				App.Current.Dispatcher.Invoke(() =>
				{
					searchItem.Matchs.Add(searchResultItem.Match);
				});
			}


			SearchResult = string.Format(Resources.Localization.Resources._0__results_in__1__files, SearchResults.SelectMany(x => x.Matchs).Count(), SearchResults.Count);

		}



		[ObservableProperty]
		private SearchInfoModel searchInfo = new SearchInfoModel();

		[ObservableProperty]
		private ObservableCollection<SearchResult> searchResults = new ObservableCollection<SearchResult>();



		[ObservableProperty]
		private bool isSearching = false;
		[ObservableProperty]
		private string searchResult;

		[RelayCommand]
		private async Task Search()
		{
			SearchResult = string.Empty;

			SearchResults.Clear();
			_ = Task.Run(() =>
			{

				searchManager.Start(new SearchParameter
				{
					SearchDirectoryPath = mainViewModel.CurrentDirPath,
					Keywords = searchInfo.Keywords,
					MatchCase = searchInfo.MatchCase,
					MatchWholeWord = searchInfo!.MatchWholeWord,

				});
				TessaWraper.Instance.Init();
			});
		}
		[RelayCommand]
		private async Task CancelSearch()
		{
			searchManager.CancelSearch();
			TessaWraper.Instance.Dispose();

		}

		[RelayCommand]
		private async Task ClearResult()
		{

			App.Current.Dispatcher.Invoke(() =>
			{
				SearchResults.Clear();

			});
			searchManager.SearchResultQueues.Clear();
			SearchResult = string.Empty;
		}
		[RelayCommand]
		private async Task RefreshSearch()
		{
			await ClearResult();
			await Search();
		}
	}
}
