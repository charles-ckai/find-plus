using find_plus.Common.Search;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Search
{
	public abstract class SearchBase : ISearch
	{
		private SearchFileInfo fileInfo;
		
		private SearchManager searchManager;

		private CancellationToken cancellationToken;

        public SearchBase(SearchFileInfo searchFileInfo, SearchManager searchManager,CancellationToken cancellationToken)
        {
			fileInfo=searchFileInfo;
			this.searchManager=searchManager;
			this.cancellationToken=cancellationToken;

		}
        public virtual string Extension => null;

		public abstract void StartSearch();


		public void AddMatch(SearchMatch searchMatch)
		{

		}
		
	}
}
