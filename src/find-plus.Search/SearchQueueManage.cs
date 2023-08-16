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
		private SearchParameter searchParameter;
		private ConcurrentQueue<string> searchQueue = new ConcurrentQueue<string>();
		private CancellationTokenSource cancellationToken = new CancellationTokenSource();
		private SearchFactory SearchFactory;
		private List<Task> searchTasks = new List<Task>();
		private object locker=new object();
		private bool isRunSearch=false;
		public SearchQueueManage(SearchFactory searchFactory)
		{
			SearchFactory = searchFactory;
		}
		private void Start()
		{
			isRunSearch = true;
			while (true)
			{
				
				//if (searchTasks.Count > 50)
				//{
				//	Task.Delay(100).Wait(cancellationToken.Token);
				//	continue;
				//}
				var task = Task.Run(() =>
				{
					Handle(cancellationToken.Token);
				}, cancellationToken.Token);

				//searchTasks.Add(task);
				if (!isRunSearch) break;
			}
		}


		private void Handle(CancellationToken ct)
		{
			if (ct.IsCancellationRequested) { ct.ThrowIfCancellationRequested(); }
			if (searchQueue.TryDequeue(out var path))
			{
				if (string.IsNullOrWhiteSpace(path))
					return;
				var search = SearchFactory.GetSearch(Path.GetExtension(path));
				search?.StartSearch(new SearchFileInfo { 
				 FullPath = path,
				  Keywords=searchParameter.Keywords,
				   MatchCase=searchParameter.MatchCase,
				    MatchWholeWord=searchParameter.MatchWholeWord,
				});
			}
		}

		public void SetParameter(SearchParameter searchParameter)
		{
			this.searchParameter = searchParameter;
			searchQueue.Clear();
			cancellationToken.Cancel();
			cancellationToken = new CancellationTokenSource();
			isRunSearch = false;
			searchTasks.Clear();
		}

		//public event SearchEventHandle 

		public void Enqueue(string path)
		{
			searchQueue.Enqueue(path);
			lock (locker)
			{
				if (!isRunSearch)
				{
					Start();
				}
			}
		}
	}
}
