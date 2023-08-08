


using System.ComponentModel;

namespace find_plus
{
    public class ApplicationContext : INotifyPropertyChanged
    {
        private string currentDirectoryPath;

        /// <summary>
        /// 当前文件夹路径
        /// </summary>
        public string CurrentDirectoyPath
        {
            get { return currentDirectoryPath; }
            set
            {
                currentDirectoryPath = value;
                PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(CurrentDirectoyPath)));

            }
        }

        public event PropertyChangedEventHandler PropertyChanged;
    }
}
