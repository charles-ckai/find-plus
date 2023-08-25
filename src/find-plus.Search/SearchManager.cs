using find_plus.Common;
using find_plus.Common.Search;
using find_plus.Search.ImageOcr;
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
			searchQueueManage.SearchResultFinishEvent += SearchQueueManage_SearchResultFinishEvent;
			searchQueueManage.SearchResultStartEvent += SearchQueueManage_SearchResultStartEvent;
		}

		private void SearchQueueManage_SearchResultStartEvent(SearchResultItem searchResultItem)
		{
			SearchResultStartEvent?.Invoke(searchResultItem);
		}

		private void SearchQueueManage_SearchResultFinishEvent(SearchResultItem searchResultItem)
		{
			TessaWraper.Instance.Dispose();

			SearchResultFinishEvent?.Invoke(searchResultItem);
		}

		private CancellationToken cancellationToken = new CancellationToken();

		public delegate void SearchResultEventHandle(SearchResultItem searchResultItem);

		public event SearchResultEventHandle? SearchResultStartEvent;


		public event SearchResultEventHandle? SearchResultFinishEvent;

		public void AddResult(SearchResultItem searchResultItem)
		{
			SearchResultQueues.Enqueue(searchResultItem);
		}

		public void Start(SearchParameter searchParameter)
		{
			if (searchParameter == null) return;
			if (!Directory.Exists(searchParameter.SearchDirectoryPath)) return;
			var filePaths = Directory.EnumerateFiles(searchParameter.SearchDirectoryPath, "*", SearchOption.AllDirectories);
			var supports = SearchFactory.GetSuportExtensions();
			filePaths = filePaths.Where(x => supports.Contains(Path.GetExtension(x)));
			searchQueueManage.SetParameter(searchParameter);


			searchQueueManage.EnqueueAll(filePaths.ToList());


		}
		public void CancelSearch()
		{
			searchQueueManage.CancelSearch();

		}
	}
}
