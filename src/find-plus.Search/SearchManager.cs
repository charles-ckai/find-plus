using find_plus.Common;
using find_plus.Common.Search;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Search
{
	public class SearchManager
	{
		private CancellationToken cancellationToken = new CancellationToken();

		public delegate void SearchResultEventHandle(SearchResultItem searchResultItem);

		public event SearchResultEventHandle? NewSearchResultEvent;

		public void AddResult(SearchResultItem searchResultItem)
		{
			NewSearchResultEvent?.Invoke(searchResultItem);
		}


	}
}
