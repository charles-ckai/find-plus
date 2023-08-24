using find_plus.Common.Search;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading;
using System.Threading.Tasks;

namespace find_plus.Search
{
	public interface ISearch
	{
        public static string[] Extensions { get; }

		public void StartSearch(SearchFileInfo searchFileInfo,CancellationToken cancellationToken);
    }
}
