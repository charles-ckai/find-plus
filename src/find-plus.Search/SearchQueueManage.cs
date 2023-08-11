using find_plus.Common.Search;
using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Search
{
	public class SearchQueueManage
	{

		private ConcurrentQueue<string> searchQueue = new ConcurrentQueue<string>();


		public delegate void SearchEventHandle();

		//public event SearchEventHandle 

		public void Start(SearchParameter searchParameter)
		{
			searchQueue.Clear();
			searchQueue.
		}
	}
}
