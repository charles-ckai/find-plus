using find_plus.Common;
using find_plus.Common.Search;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Search
{
	public class SearchManager
	{
		private List<ISearch> searches = new List<ISearch>();
		public SearchManager()
		{
			var searchTypes = Assembly.GetExecutingAssembly().GetTypes().Where(x => x.IsAssignableFrom(typeof(ISearch)) && !x.IsAbstract && !x.IsInterface).ToList();

			foreach (var searchType in searchTypes)
			{
				var searchItem = Activator.CreateInstance(searchType) as ISearch;
				searches.Add(searchItem);
			}
		}
		private CancellationToken cancellationToken = new CancellationToken();

		public delegate void SearchResultEventHandle(SearchResultItem searchResultItem);

		public event SearchResultEventHandle? NewSearchResultEvent;

		public void AddResult(SearchResultItem searchResultItem)
		{
			NewSearchResultEvent?.Invoke(searchResultItem);
		}

		public void Start(SearchParameter searchParameter)
		{
			if (searchParameter == null) return;
			if (!Directory.Exists(searchParameter.SearchDirectoryPath)) return;

			var filePaths = Directory.EnumerateFiles(searchParameter.SearchDirectoryPath);
		}
	}
}
