using find_plus.Common;
using find_plus.Common.Search;
using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Search
{
	public class SearchManager
	{
		private SearchFactory SearchFactory;
		private SearchQueueManage searchQueueManage;

		public ConcurrentQueue<SearchResultItem> SearchResultQueues = new ConcurrentQueue<SearchResultItem>();

		public SearchManager(SearchFactory searchFactory, SearchQueueManage searchQueueManage)
		{
			SearchFactory = searchFactory;
			this.searchQueueManage = searchQueueManage;
		}
		private CancellationToken cancellationToken = new CancellationToken();

		public delegate void SearchResultEventHandle(SearchResultItem searchResultItem);

		public event SearchResultEventHandle? NewSearchResultEvent;

		public void AddResult(SearchResultItem searchResultItem)
		{
			SearchResultQueues.Enqueue(searchResultItem);
		}

		public void Start(SearchParameter searchParameter)
		{
			if (searchParameter == null) return;
			if (!Directory.Exists(searchParameter.SearchDirectoryPath)) return;
			var filePaths = Directory.EnumerateFiles(searchParameter.SearchDirectoryPath,"*", SearchOption.AllDirectories);
			var supports = SearchFactory.GetSuportExtensions();
			filePaths = filePaths.Where(x => supports.Contains(Path.GetExtension(x)));
			searchQueueManage.SetParameter(searchParameter);

			foreach (var item in filePaths)
			{
				searchQueueManage.Enqueue(item);
			}
			
		}
		public void CancelSearch()
		{
			searchQueueManage.CancelSearch();

		}
	}
}
