using find_plus.Common.Search;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Search
{
	public abstract class SearchBase 
	{
		protected SearchFileInfo fileInfo;

		protected SearchManager searchManager;

		protected CancellationToken cancellationToken;



		public SearchBase(SearchFileInfo searchFileInfo, SearchManager searchManager, CancellationToken cancellationToken)
		{
			fileInfo = searchFileInfo;
			this.searchManager = searchManager;
			this.cancellationToken = cancellationToken;

		}


		public void AddMatch(SearchMatch searchMatch)
		{
			if (searchMatch == null) return;
			SearchResultItem item = new SearchResultItem()
			{
				Match = searchMatch,
				FullPath = fileInfo.FullPath,
				FileName = Path.GetFileName(fileInfo.FullPath),
			};
			searchManager.AddResult(item);
		}

	}
}
